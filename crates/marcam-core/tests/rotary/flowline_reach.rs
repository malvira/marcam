//! Rotary flowline keeps its tool's shank out of the stock (Mar's impeller: a 2 mm ball with
//! 6 mm of flutes finishing the blade sides went 0.36 mm into the 0.3 mm the roughing left
//! beside them: "HOLDER/SHANK COLLISION: 55 move(s)"). Its passes are broken where the flutes
//! cannot reach, the tool goes up and comes down again, and that stock is left uncut.

use marcam::{
    collision_check, plan_with_mesh, plan_with_mesh_cached, profiles::builtin_machine, Job, Mesh,
    Move, PlanCache,
};
use serde_json::{json, Value};

/// A hub (radius 4) with four blades to radius 10, upright.
fn bladed() -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, 120).triangles;
    for k in 0..4 {
        let (s, c) = (k as f64 * 90.0).to_radians().sin_cos();
        let p = |x: f64, y: f64, z: f64| [x, y * c - z * s, y * s + z * c];
        let ring = |x: f64| {
            [
                p(x, -0.6, 0.0),
                p(x, 0.6, 0.0),
                p(x, 0.6, 10.0),
                p(x, -0.6, 10.0),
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
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

/// (as `rotary_wall_leaning.rs`'s) A hub (radius 4) with four blades 1.2 mm thick out to radius 10, each with a lip 2 mm high
/// at its top reaching `lip` mm over the channel on one side, turning `twist` degrees a mm
/// along X, from X -18 to -8.
fn lipped(lip: f64, twist: f64) -> Mesh {
    let hub = marcam::job::Profile {
        points: vec![[-26.0, 4.0], [0.0, 4.0]],
        beyond_front: None,
    };
    let mut t = Mesh::revolve(&hub, 120).triangles;
    let (x0, x1, n) = (-18.0, -8.0, 40);
    // (its section, the root inside the hub; the lip's underside at radius 8)
    let sec = [
        (-0.6, 0.0),
        (0.6, 0.0),
        (0.6, 8.0),
        (0.6 + lip, 8.0),
        (0.6 + lip, 10.0),
        (-0.6, 10.0),
    ];
    let m = sec.len();
    for k in 0..4 {
        let ring = |x: f64| -> Vec<[f64; 3]> {
            let (s, c) = (k as f64 * 90.0 + twist * (x - x0)).to_radians().sin_cos();
            sec.iter()
                .map(|&(y, z)| [x, y * c - z * s, y * s + z * c])
                .collect()
        };
        let rings: Vec<Vec<[f64; 3]>> = (0..=n)
            .map(|i| ring(x0 + (x1 - x0) * i as f64 / n as f64))
            .collect();
        for w in rings.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            for i in 0..m {
                let j = (i + 1) % m;
                t.push([a[i], a[j], b[j]]);
                t.push([a[i], b[j], b[i]]);
            }
        }
        // (the ends: fanned from the lip's inner corner, inside the section)
        for (r, flip) in [(&rings[0], true), (&rings[n], false)] {
            for i in [3, 4, 5, 0] {
                let j = (i + 1) % m;
                t.push(if flip {
                    [r[2], r[j], r[i]]
                } else {
                    [r[2], r[i], r[j]]
                });
            }
        }
    }
    Mesh {
        triangles: t,
        faces: Vec::new(),
    }
}

/// A rough finish with a long-fluted ball (T1, leaving 0.3 mm), then the flowline with a ball
/// whose flutes are `flutes` long (T2).
fn job(flutes: f64, extra: Value) -> Job {
    build(flutes, extra, 0.3, true)
}

/// [`job`] with the roughing leaving `leave` mm (`with_rough` false: no roughing at all).
fn build(flutes: f64, extra: Value, leave: f64, with_rough: bool) -> Job {
    let mut flow = json!({"type": "rotary_flowline", "tool": 2, "x_range": [-17.0, -9.0],
        "stepover_mm": 0.25, "sample_mm": 0.25, "wall_height": 1.0, "span": "sector",
        "tolerance": 0.005, "feed": 375.0, "plunge_feed": 60.0, "sides": "both"});
    flow.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    let rough = json!({"type": "rotary_parallel", "tool": 1, "x_range": [-17.0, -9.0],
        "a_range": [0.0, 360.0], "pattern": "circular", "stepover_mm": 0.5, "sample_mm": 0.25,
        "sample_deg": 2.0, "leave_axial": leave, "leave_radial": leave, "finish": 0.7,
        "tolerance": 0.01, "feed": 375.0, "plunge_feed": 60.0});
    let rough_op = with_rough;
    Job::from_json(
        &json!({"schema_version": "0.1", "name": "t", "stock": {"radius": 11.0, "length": 40.0},
            "clearance": 3.0, "spindle_rpm": 12000, "part": {"mesh": {"file": "p.stl"}},
            "tools": [
                {"number": 1, "description": "rough", "kind": "ball", "diameter": 2.0, "flute_length": 30.0},
                {"number": 2, "description": "finish", "kind": "ball", "diameter": 2.0, "flute_length": flutes}],
            "programs": [{"name": "p", "title": "p",
                "operations": if rough_op { vec![rough, flow] } else { vec![flow] }}]})
        .to_string(),
    )
    .unwrap()
}

/// The collisions the holder and shank check finds in each program: (moves, deepest).
fn hits(j: &Job, mesh: &Mesh) -> (Vec<marcam::Toolpath>, usize, f64) {
    let tps = plan_with_mesh(j, Some(mesh)).unwrap();
    let m = builtin_machine("makera-z1-4axis").unwrap();
    let reps = collision_check(j, &tps, &m.post).unwrap();
    let n = reps.iter().map(|r| r.count).sum();
    let d = reps.iter().map(|r| r.max_depth).fold(0.0, f64::max);
    (tps, n, d)
}

/// The posted program verifies, nothing is cut into the part, and no rapid goes through the
/// stock.
fn clean(j: &Job, tps: &[marcam::Toolpath], mesh: &Mesh) {
    let m = builtin_machine("makera-z1-4axis").unwrap();
    for tp in tps {
        let issues =
            marcam::verify_gcode(&marcam::post(tp, &m.post), &marcam::limits_for(tp, &m.post));
        assert!(issues.is_empty(), "{issues:?}");
    }
    for g in marcam::gouge_check(j, tps, Some(mesh)).unwrap() {
        assert!(g.max_depth < 0.01 && g.ops.is_empty(), "{g:?}");
    }
    let sim = marcam::simulate_job(j, tps, Some(mesh), 0.2, 180, 0.05).unwrap();
    for (name, st, _) in &sim.programs {
        assert!(
            st.rapid_hits.is_empty(),
            "{name}: rapids {:?}",
            st.rapid_hits
        );
    }
}

/// The flowline's cutting moves (the ones after the last operation's marker that feed).
fn cutting(tps: &[marcam::Toolpath]) -> usize {
    let m = &tps[0].moves;
    let from = m
        .iter()
        .rposition(|x| matches!(x, Move::Operation { .. }))
        .unwrap();
    m[from..]
        .iter()
        .filter(|x| {
            matches!(
                x,
                Move::Cut { .. } | Move::Plunge { .. } | Move::Pose { feed: Some(_), .. }
            )
        })
        .count()
}

/// The flowline kept a share of the cutting moves it plans with flutes that reach (`min` per
/// cent): moves left out are the exception, not the rule.
fn covered(tps: &[marcam::Toolpath], mesh: &Mesh, extra: Value, leave: f64, min: usize) {
    let full = plan_with_mesh(&build(30.0, extra, leave, true), Some(mesh)).unwrap();
    let (kept, all) = (cutting(tps), cutting(&full));
    assert!(
        kept * 100 >= all * min,
        "{kept} of {all} cutting moves kept"
    );
}

fn left_out(tps: &[marcam::Toolpath]) -> Option<&String> {
    tps[0]
        .notes
        .iter()
        .find(|n| n.contains("rotary flowline") && n.contains("left out"))
}

/// Flutes too short to reach the blades' roots: the passes there are left out, the shank is
/// clear everywhere else, nothing is cut that should not be, and a warning says so.
#[test]
fn the_shank_stays_out_of_the_stock_left_by_the_roughing() {
    let mesh = bladed();
    let j = job(3.0, json!({}));
    let (tps, n, d) = hits(&j, &mesh);
    assert_eq!(
        n, 0,
        "{n} move(s) with the shank in the stock, up to {d} mm"
    );
    let note = left_out(&tps).unwrap_or_else(|| panic!("no warning: {:?}", tps[0].notes));
    assert!(
        note.contains("needs") && note.contains("mm of flutes"),
        "{note}"
    );
    covered(&tps, &mesh, json!({}), 0.3, 35);
    clean(&j, &tps, &mesh);
}

/// Flutes that reach: nothing left out, and the flowline's cutting moves are those it plans
/// alone (with no roughing before it, the stock it is planned on is the bar).
#[test]
fn long_flutes_lose_nothing() {
    let mesh = bladed();
    let (tps, n, _) = hits(&job(30.0, json!({})), &mesh);
    assert_eq!(n, 0);
    assert!(left_out(&tps).is_none(), "{:?}", tps[0].notes);
    let alone = plan_with_mesh(&build(30.0, json!({}), 0.3, false), Some(&mesh)).unwrap();
    assert!(cutting(&alone) > 1000, "{}", cutting(&alone));
    assert_eq!(cutting(&tps), cutting(&alone));
}

/// The same over the axis (no blade sides): the shank stays out, with the passes kept where it
/// is clear.
#[test]
fn over_the_axis_too() {
    let mesh = bladed();
    let j = job(3.0, json!({"sides": "over_axis"}));
    let (tps, n, d) = hits(&j, &mesh);
    assert_eq!(
        n, 0,
        "{n} move(s) with the shank in the stock, up to {d} mm"
    );
    assert!(left_out(&tps).is_some(), "{:?}", tps[0].notes);
    covered(&tps, &mesh, json!({"sides": "over_axis"}), 0.3, 20);
    clean(&j, &tps, &mesh);
}

/// Blades with a lip over their channels, twisting along X (the impeller's): the stock beside
/// a lip stands where the tool comes down. Moves are left out where the shank would go in, the
/// rest kept; nothing is cut that should not be, nothing collides, no rapid goes through stock.
#[test]
fn a_lip_over_the_channel_keeps_the_shank_out_of_the_stock() {
    for twist in [3.0, -3.0] {
        let mesh = lipped(2.0, twist);
        let j = job(3.0, json!({}));
        let (tps, n, d) = hits(&j, &mesh);
        assert_eq!(n, 0, "twist {twist}: {n} move(s), up to {d} mm");
        assert!(left_out(&tps).is_some(), "{:?}", tps[0].notes);
        covered(&tps, &mesh, json!({}), 0.3, 20);
        clean(&j, &tps, &mesh);
    }
}

/// The stock all round the bar: 3 mm from the axis before X -5, `deep` mm after it.
fn stepped(deep: f32) -> marcam::sim::RadialMap {
    use marcam::job::Stock;
    use marcam::sim::{Grid, RadialMap};
    let grid = Grid::new(-13.0, 2.0, 0.3, 180);
    let mut map = RadialMap::of_stock(
        grid,
        &Stock {
            radius: 30.0,
            length: 12.0,
            section: None,
        },
    );
    for i in 0..grid.nx {
        let floor = if grid.x(i) < -5.0 { 3.0 } else { deep };
        for j in 0..grid.na {
            map.r[i * grid.na + j] = floor;
        }
    }
    map
}

fn bar_path(moves: Vec<Move>) -> marcam::Toolpath {
    marcam::Toolpath {
        name: String::new(),
        title: String::new(),
        tool: None,
        notes: Vec::new(),
        note_ops: Vec::new(),
        reset_a: false,
        safe_r: 32.0,
        reliefs: Vec::new(),
        passes: Vec::new(),
        moves,
        origin_comment: None,
        plunge_limit: None,
        ramp_angle: None,
        post: None,
    }
}

/// Where the shank would go into the stock all along a pass (the stock 25 mm from the axis
/// where the tool is 3 mm from it, its flutes 18 mm), the pass is left out whole: nothing plunges
/// or cuts there, and the tool stays up.
#[test]
fn a_pass_the_shank_cannot_reach_is_left_out_whole() {
    use marcam::collision::ToolBody;
    use marcam::dropcutter::Cutter;
    use marcam::job::{Tool, ToolShape};
    use marcam::strategy::flowline_reach::keep_shank_clear;
    let mut map = stepped(25.0);
    let tool = Tool {
        flute_length: Some(18.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 2.0 })
    };
    let body = ToolBody::of(&tool);
    let cut = |x: f64| Move::Cut {
        x,
        r: 3.0,
        a: 0.0,
        feed: 300.0,
        plunge_cap: 60.0,
    };
    let moves = vec![
        Move::Rapid {
            x: Some(-4.5),
            r: Some(32.0),
            a: Some(0.0),
        },
        Move::Plunge { r: 3.0, feed: 60.0 },
        cut(-3.0),
        cut(-2.0),
        Move::Rapid {
            x: None,
            r: Some(32.0),
            a: None,
        },
    ];
    let (out, rep) = keep_shank_clear(
        &moves,
        Some((-4.5, 32.0, 0.0)),
        &mut map,
        (30.0, -12.0, 0.0),
        2,
        &Cutter::Ball { radius: 1.0 },
        &body,
        32.0,
        60.0,
        &bar_path,
    );
    assert_eq!((rep.dropped, rep.no_way_in), (3, 0), "{rep:?}");
    let cuts: Vec<_> = out
        .iter()
        .filter(|m| matches!(m, Move::Plunge { .. } | Move::Cut { .. }))
        .collect();
    assert!(cuts.is_empty(), "{cuts:?} (all of {out:?})");
}

/// A rapid down that follows moves left out is left out too (planned from where the tool was
/// planned to be, it would be a partial move that, from where the tool is, cuts across the
/// stock): the tool stays where it is, and the cuts after it come in by the way in to their
/// start: across at the safe radius and straight down, never across below it.
#[test]
fn a_rapid_down_after_moves_left_out_comes_straight_down() {
    use marcam::collision::ToolBody;
    use marcam::dropcutter::Cutter;
    use marcam::job::{Tool, ToolShape};
    use marcam::strategy::flowline_reach::keep_shank_clear;
    let mut map = stepped(25.0);
    let tool = Tool {
        flute_length: Some(18.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 2.0 })
    };
    let body = ToolBody::of(&tool);
    let cut = |x: f64, r: f64| Move::Cut {
        x,
        r,
        a: 0.0,
        feed: 300.0,
        plunge_cap: 60.0,
    };
    let rapid = |x: Option<f64>, r: Option<f64>| Move::Rapid { x, r, a: Some(0.0) };
    let moves = vec![
        rapid(Some(-4.5), Some(32.0)),
        // (22 mm down in the stock: left out)
        cut(-4.5, 3.0),
        // (planned from there: down and across, to where the stock is shallow)
        rapid(Some(-8.0), Some(5.0)),
        cut(-8.5, 5.0),
        cut(-9.0, 5.0),
        rapid(None, Some(32.0)),
    ];
    let (out, rep) = keep_shank_clear(
        &moves,
        Some((-4.5, 32.0, 0.0)),
        &mut map,
        (30.0, -12.0, 0.0),
        2,
        &Cutter::Ball { radius: 1.0 },
        &body,
        32.0,
        60.0,
        &bar_path,
    );
    assert_eq!(rep.dropped, 1, "{rep:?}");
    assert_eq!(rep.no_way_in, 0, "{rep:?}");
    // (the cuts after it are kept)
    let kept = out.iter().filter(|m| matches!(m, Move::Cut { .. })).count();
    assert_eq!(kept, 2, "{out:?}");
    // (and where the tool is, move by move: no move goes down and across at once below the
    // safe radius)
    let (mut x, mut r) = (-4.5, 32.0);
    for m in &out {
        let (nx, nr) = match *m {
            Move::Rapid { x: nx, r: nr, .. } => (nx.unwrap_or(x), nr.unwrap_or(r)),
            Move::Plunge { r: nr, .. } => (x, nr),
            Move::Cut { x: nx, r: nr, .. } => (nx, nr),
            _ => (x, r),
        };
        if matches!(m, Move::Rapid { .. }) {
            assert!(
                (nx - x).abs() < 1e-9 || nr > 31.99,
                "{m:?} goes across from {x}, {r} to {nx}, {nr}: {out:?}"
            );
        }
        (x, r) = (nx, nr);
    }
}

/// The flowline as it clears the stock the moves before it left is kept in the plan cache for
/// those moves: planning with the cache gives what planning from scratch gives after every edit
/// (the roughing's leave, back again, a later operation added), the flowline's own plan reused
/// all the while.
#[test]
fn the_cleared_path_is_cached_for_the_moves_before_it() {
    let mesh = bladed();
    let (a, b) = (job(3.0, json!({})), build(3.0, json!({}), 0.6, true));
    let mut cache = PlanCache::new();
    let plan = |j: &Job, c: &mut PlanCache| plan_with_mesh_cached(j, Some(&mesh), c).unwrap();
    let first = plan(&a, &mut cache);
    assert_eq!(first, plan_with_mesh(&a, Some(&mesh)).unwrap());
    assert!(left_out(&first).is_some(), "{:?}", first[0].notes);
    // (the two operations, and the flowline cleared)
    assert_eq!(cache.len(), 3);
    // (nothing changed: all of it reused)
    assert_eq!(plan(&a, &mut cache), first);
    assert_eq!(cache.take_counts(), (2, 2));
    assert_eq!(cache.len(), 3);
    // (the roughing leaves more: the flowline as planned is reused, cleared of other stock)
    let second = plan(&b, &mut cache);
    assert_eq!(second, plan_with_mesh(&b, Some(&mesh)).unwrap());
    assert_ne!(second, first);
    assert_eq!(cache.len(), 5);
    // (and back: the clearing kept for those moves)
    assert_eq!(plan(&a, &mut cache), first);
    assert_eq!(cache.len(), 5);
}

/// A big ball (6 mm): the test of a rapid's way in, with the ball 0.5 mm wider, reaches 3.5 mm
/// either side, so the columns of the stock it copies for the test must too. A wall of stock 3.2
/// mm from the tool (12 mm high) is touched by the wide ball at every height up to 8 mm: the way
/// in must come down no lower than 9 mm, not to 6 mm where the columns the first tests cut would
/// read as already cut.
#[test]
fn a_big_ball_is_tested_against_the_stock_as_far_as_it_reaches() {
    use marcam::collision::ToolBody;
    use marcam::dropcutter::Cutter;
    use marcam::job::{Tool, ToolShape};
    use marcam::strategy::flowline_reach::keep_shank_clear;
    let mut map = stepped(12.0);
    let tool = Tool {
        flute_length: Some(8.0),
        shank_diameter: Some(8.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 6.0 })
    };
    let body = ToolBody::of(&tool);
    let rapid = |x: Option<f64>, r: Option<f64>| Move::Rapid { x, r, a: Some(0.0) };
    let moves = vec![
        rapid(Some(-4.5), Some(32.0)),
        // (9 mm down in the stock, its 8 mm shank in it from 8 mm up: left out)
        Move::Cut {
            x: -4.5,
            r: 3.0,
            a: 0.0,
            feed: 300.0,
            plunge_cap: 60.0,
        },
        // (a rapid planned from there, over where the tool is not: the way in to it)
        rapid(Some(-8.2), Some(5.0)),
        Move::Cut {
            x: -9.0,
            r: 5.0,
            a: 0.0,
            feed: 300.0,
            plunge_cap: 60.0,
        },
        rapid(None, Some(32.0)),
    ];
    let (out, rep) = keep_shank_clear(
        &moves,
        Some((-4.5, 32.0, 0.0)),
        &mut map,
        (30.0, -12.0, 0.0),
        2,
        &Cutter::Ball { radius: 3.0 },
        &body,
        32.0,
        60.0,
        &bar_path,
    );
    assert_eq!(rep.dropped, 1, "{rep:?}");
    assert_eq!(rep.no_way_in, 0, "{rep:?}");
    let low = out
        .iter()
        .filter_map(|m| match m {
            Move::Rapid {
                x: Some(x),
                r: Some(r),
                ..
            } if *r < 31.9 && (*x + 8.2).abs() < 1e-9 => Some(*r),
            _ => None,
        })
        .fold(f64::INFINITY, f64::min);
    assert!(
        low >= 9.0 - 1e-9,
        "comes down to {low} mm by rapid: {out:?}"
    );
}

/// What the plan says: the moves left out for the shank or holder with the flutes or stickout
/// that would reach, and the ones with no way in on their own line (no "needs" with nothing to
/// need).
#[test]
fn the_warnings_say_why_moves_were_left_out() {
    use marcam::collision::ToolBody;
    use marcam::job::{Tool, ToolShape};
    use marcam::strategy::flowline_reach::{warnings, Reach};
    let tool = Tool {
        flute_length: Some(6.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 2.0 })
    };
    let body = ToolBody::of(&tool);
    let shank = Reach {
        dropped: 3,
        shank: 0.4,
        changed: true,
        ..Reach::default()
    };
    let w = warnings(&shank, &body, 2);
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].contains("3 move(s) left out")
            && w[0].contains("shank would go up to 0.40 mm")
            && w[0].contains("T2 needs")
            && w[0].contains("mm of flutes (it has 6.0 mm)"),
        "{}",
        w[0]
    );
    let none = Reach {
        no_way_in: 2,
        changed: true,
        ..Reach::default()
    };
    let w = warnings(&none, &body, 2);
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].contains("2 move(s) left out: no way down") && !w[0].contains("needs"),
        "{}",
        w[0]
    );
    let both = Reach {
        dropped: 1,
        holder: 0.2,
        no_way_in: 1,
        ..none
    };
    let w = warnings(&both, &body, 2);
    assert_eq!(w.len(), 2, "{w:?}");
    assert!(
        w[0].contains("holder") && w[0].contains("of stickout"),
        "{}",
        w[0]
    );
    assert!(warnings(&Reach::default(), &body, 2).is_empty());
}

/// A rapid down to a pass's start whose ball takes the stock there (the stock 3 mm from the axis
/// where the tool comes down to 2.9) is not made, whatever the shank does, with the cut after it
/// kept.
fn rapid_into_stock(deep: f32, shank_flagged: bool) {
    use marcam::collision::ToolBody;
    use marcam::dropcutter::Cutter;
    use marcam::job::{Tool, ToolShape};
    use marcam::strategy::flowline_reach::keep_shank_clear;
    let mut map = stepped(deep);
    let tool = Tool {
        flute_length: Some(18.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 2.0 })
    };
    let body = ToolBody::of(&tool);
    let rapid = |x: Option<f64>, r: Option<f64>| Move::Rapid { x, r, a: Some(0.0) };
    let moves = vec![
        rapid(Some(-8.0), Some(32.0)),
        rapid(None, Some(2.9)),
        rapid(None, Some(32.0)),
        rapid(Some(-4.5), None),
        Move::Cut {
            x: -4.5,
            r: 3.0,
            a: 0.0,
            feed: 300.0,
            plunge_cap: 60.0,
        },
        rapid(None, Some(32.0)),
    ];
    let (out, rep) = keep_shank_clear(
        &moves,
        Some((-8.0, 32.0, 0.0)),
        &mut map,
        (30.0, -12.0, 0.0),
        2,
        &Cutter::Ball { radius: 1.0 },
        &body,
        32.0,
        60.0,
        &bar_path,
    );
    assert!(rep.changed, "{rep:?}");
    // (the cut 22 mm down in the stock goes into it by the shank, the one 7 mm down does not)
    assert_eq!(rep.dropped, usize::from(shank_flagged), "{rep:?}");
    let low: Vec<_> = out
        .iter()
        .filter(|m| matches!(m, Move::Rapid { r: Some(r), .. } if *r < 30.0))
        .collect();
    assert!(low.is_empty(), "{low:?} (all of {out:?})");
    let cuts = out.iter().filter(|m| matches!(m, Move::Cut { .. })).count();
    assert_eq!(cuts, usize::from(!shank_flagged), "{out:?}");
}

#[test]
fn a_rapid_down_through_the_stock_is_left_out() {
    rapid_into_stock(25.0, true);
}

/// The same where no move reaches the shank into the stock: the rapid is tested all the same.
#[test]
fn a_rapid_down_through_the_stock_is_left_out_with_no_shank_problem() {
    rapid_into_stock(10.0, false);
}

/// The shape of a flowline pass's entry on a wall of stock beside the pass (the passes beside
/// it left it): a pose rapid to 0.5 mm over the start, then the plunge and the cuts. The ball
/// 0.5 mm wider takes the wall at every height down to the wall's top (20 mm up), the real ball
/// and the shank do not: the rapid is left out, the tool comes down from the safe radius at the
/// plunge feed, and the plunge and the cuts are kept (not the pass left out for want of a way).
fn entry_beside_a_wall(comment: bool) {
    use marcam::collision::ToolBody;
    use marcam::dropcutter::Cutter;
    use marcam::job::{Tool, ToolShape};
    use marcam::strategy::flowline_reach::{keep_shank_clear, warnings};
    let mut map = stepped(20.0);
    let tool = Tool {
        flute_length: Some(18.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 2.0 })
    };
    let body = ToolBody::of(&tool);
    let pose = |x: f64, r: f64, feed: Option<f64>| Move::Pose {
        tip: marcam::kinematics::to_part([x, 0.0, r], 0.0),
        axis: marcam::kinematics::to_part([0.0, 0.0, 1.0], 0.0),
        feed,
    };
    // (the wall at X -5, the pass 1.1 mm from it: its ball 1 mm wide clears it, 1.5 does not)
    let mut moves = vec![
        pose(-6.1, 32.0, None),
        pose(-6.1, 3.6, None),
        pose(-6.1, 3.1, Some(60.0)),
        pose(-7.0, 3.1, Some(375.0)),
        pose(-8.0, 3.1, Some(375.0)),
        pose(-8.0, 32.0, None),
    ];
    if comment {
        // (a move with no position between the rapid left out and the plunge)
        moves.insert(
            2,
            Move::Comment {
                text: "between".into(),
            },
        );
    }
    let (out, rep) = keep_shank_clear(
        &moves,
        Some((-6.1, 32.0, 0.0)),
        &mut map,
        (30.0, -12.0, 0.0),
        2,
        &Cutter::Ball { radius: 1.0 },
        &body,
        32.0,
        60.0,
        &bar_path,
    );
    assert_eq!((rep.dropped, rep.no_way_in), (0, 0), "{rep:?}");
    assert!(rep.changed, "{rep:?}");
    assert!(warnings(&rep, &body, 2).is_empty());
    let z = |m: &Move| match m {
        Move::Pose { tip, .. } => tip[2],
        _ => f64::NAN,
    };
    // (no rapid below the wall's top, 20 mm up: the way in is by rapid to just over it and
    // from there at the feed)
    let low_rapids: Vec<_> = out
        .iter()
        .filter(|m| matches!(m, Move::Pose { feed: None, .. }) && z(m) < 20.0)
        .collect();
    assert!(low_rapids.is_empty(), "{low_rapids:?} (all of {out:?})");
    // (the plunge and both cuts kept: the dive from the safe radius comes down to the plunge's
    // end, 3.1, and no feed move ends anywhere the planned path did not feed to: not at the
    // rapid's end, 3.6, in the air)
    let feed = |m: &&Move| matches!(m, Move::Pose { feed: Some(_), .. });
    let fed: Vec<_> = out.iter().filter(feed).collect();
    assert_eq!(fed.len(), 3, "{out:?}");
    let planned: Vec<_> = moves.iter().filter(feed).collect();
    for m in &fed {
        let Move::Pose { tip, .. } = m else {
            unreachable!()
        };
        assert!(
            planned
                .iter()
                .any(|q| matches!(q, Move::Pose { tip: t, .. } if t == tip)),
            "a feed move ends at {tip:?}, where the planned path fed to no point: {out:?}"
        );
    }
}

#[test]
fn an_entry_rapid_beside_a_wall_comes_in_from_above_at_the_plunge_feed() {
    entry_beside_a_wall(false);
}

/// The same with a comment between the rapid and the plunge: it changes nothing.
#[test]
fn a_comment_between_the_rapid_and_the_plunge_changes_nothing() {
    entry_beside_a_wall(true);
}

// (2026-12-19) The lead-in: how far over a pass's start the way in stops rapiding.

/// The entry of [`entry_beside_a_wall`] (a pass 1.1 mm from a wall of stock, the ball 1 mm wide
/// so it clears it by 0.1 mm) planned with the lead-in `lead` for its rapid, and, `pencil`, with
/// the pass between the pencil comments: the moves out, and the length of them fed (mm).
fn way_in(lead: Option<(f64, f64)>, pencil: bool) -> (Vec<Move>, f64) {
    use marcam::collision::ToolBody;
    use marcam::dropcutter::Cutter;
    use marcam::job::{Tool, ToolShape};
    use marcam::strategy::flowline_reach::{
        is_marker, keep_shank_clear, keep_shank_clear_with, LeadIn, PENCIL_OFF, PENCIL_ON,
    };
    let mut map = stepped(20.0);
    let tool = Tool {
        flute_length: Some(18.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 2.0 })
    };
    let body = ToolBody::of(&tool);
    let pose = |x: f64, r: f64, feed: Option<f64>| Move::Pose {
        tip: marcam::kinematics::to_part([x, 0.0, r], 0.0),
        axis: marcam::kinematics::to_part([0.0, 0.0, 1.0], 0.0),
        feed,
    };
    let comment = |t: &str| Move::Comment { text: t.into() };
    // (the rapid planned to the lead-in over the start, as the generator makes it)
    let over = lead.map_or(0.5, |l| if pencil { l.1 } else { l.0 });
    let mut moves = vec![
        pose(-6.1, 32.0, None),
        pose(-6.1, 3.1 + over, None),
        pose(-6.1, 3.1, Some(60.0)),
        pose(-7.0, 3.1, Some(375.0)),
        pose(-8.0, 3.1, Some(375.0)),
        pose(-8.0, 32.0, None),
    ];
    if pencil {
        moves.insert(0, comment(PENCIL_ON));
        moves.push(comment(PENCIL_OFF));
    }
    let args = (
        Some((-6.1, 32.0, 0.0)),
        (30.0, -12.0, 0.0),
        2,
        Cutter::Ball { radius: 1.0 },
    );
    let (out, rep) = match lead {
        None => keep_shank_clear(
            &moves, args.0, &mut map, args.1, args.2, &args.3, &body, 32.0, 60.0, &bar_path,
        ),
        Some((general, pencil)) => keep_shank_clear_with(
            &moves,
            args.0,
            &mut map,
            args.1,
            args.2,
            &args.3,
            &body,
            32.0,
            60.0,
            LeadIn { general, pencil },
            None,
            &bar_path,
        ),
    };
    assert_eq!((rep.dropped, rep.no_way_in), (0, 0), "{rep:?}");
    assert!(!out.iter().any(is_marker), "{out:?}");
    // (fed: the distance of the feed moves, the plunges)
    let mut at: Option<[f64; 3]> = None;
    let mut fed = 0.0;
    for m in &out {
        if let Move::Pose { tip, feed, .. } = m {
            if let (Some(p), Some(_)) = (at, feed) {
                fed += (0..3).map(|i| (tip[i] - p[i]).powi(2)).sum::<f64>().sqrt();
            }
            at = Some(*tip);
        }
    }
    (out, fed)
}

/// Whether a rapid of `out` takes stock of the wall (20 mm up beside the pass) with the real ball.
fn rapid_takes_stock(out: &[Move]) -> bool {
    use marcam::dropcutter::Cutter;
    let mut map = stepped(20.0);
    let ball = Cutter::Ball { radius: 1.0 };
    let tp = bar_path(
        std::iter::once(Move::ToolChange { tool: 2, rpm: 0 })
            .chain(out.iter().cloned())
            .collect(),
    );
    marcam::sim::segments(std::slice::from_ref(&tp))
        .iter()
        .any(|s| marcam::sim::apply_segment(&mut map, s, Some(&ball), 0.4).rapid_hit)
}

/// Not set: the way in is what it was (the default lead-in is the old 0.5 mm, in every pass).
#[test]
fn the_default_lead_in_is_the_old_way_in() {
    let (old, fed) = way_in(None, false);
    let (new, fed2) = way_in(Some((0.5, 0.5)), false);
    assert_eq!(old, new);
    assert_eq!(fed, fed2);
    // (the pencil comments change nothing at the same lead-in)
    let (pen, fed3) = way_in(Some((0.5, 0.5)), true);
    assert_eq!(pen, new);
    assert_eq!(fed3, fed);
    assert!(!rapid_takes_stock(&old));
}

/// A shorter lead-in: the rapid, with the ball only that much wider, is clear of the wall where
/// the 0.5 one was not, so the way in comes down closer and feeds less; the rapid still takes no
/// stock (with the real ball); the general lead-in leaves the pencil's alone and the other way
/// round.
#[test]
fn a_shorter_lead_in_feeds_less_and_a_rapid_never_takes_stock() {
    let (long, fed_long) = way_in(Some((0.5, 0.5)), true);
    let (short, fed_short) = way_in(Some((0.5, 0.05)), true);
    assert!(fed_short < 0.2 * fed_long, "{fed_short} against {fed_long}");
    assert!(!rapid_takes_stock(&long), "{long:?}");
    assert!(!rapid_takes_stock(&short), "{short:?}");
    // (not a pencil pass: the pencil's lead-in is not used)
    let (other, fed_other) = way_in(Some((0.5, 0.05)), false);
    assert_eq!(fed_other, fed_long);
    assert_eq!(other, long);
    // (and the general one is)
    let (gen, fed_gen) = way_in(Some((0.05, 0.5)), false);
    assert!(fed_gen < 0.2 * fed_long, "{fed_gen}");
    assert!(!rapid_takes_stock(&gen), "{gen:?}");
}

// (2026-12-25) The skin of stock at the bar's front face.

/// A bar 10 mm in radius, its front at X 0, and passes 4 mm deep along X that end 1.15 mm from
/// the front: the 2 mm ball reaches X -0.15 and leaves a skin of stock 0.15 mm thick at the
/// front face, the bar's full radius high. The stock map (cells 0.3 mm along X, cut where the
/// tool covers their centre, the bar's last cell's centre past its front) has none of it. A
/// pass after them starts at X -1, the ball reaching the front: its entry rapid, down to
/// 0.5 mm over the floor the passes left, went through that skin with the ball's side (Mar's
/// impeller finished on a bar not roughed, the flowline's pencil pass at the channel's end:
/// "RAPIDS THROUGH THE STOCK: 5"). No rapid goes below the skin's top now: the tool comes down
/// over it by rapid and from there at the plunge feed, and the pass is cut.
#[test]
fn a_rapid_down_beside_the_bars_front_stays_over_the_skin_left_there() {
    use marcam::collision::ToolBody;
    use marcam::dropcutter::Cutter;
    use marcam::job::{Stock, Tool, ToolShape};
    use marcam::sim::{Grid, RadialMap};
    use marcam::strategy::flowline_reach::keep_shank_clear;
    let mut map = RadialMap::of_stock(
        Grid::new(-13.0, 2.0, 0.3, 180),
        &Stock {
            radius: 10.0,
            length: 12.0,
            section: None,
        },
    );
    let tool = Tool {
        flute_length: Some(18.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 2.0 })
    };
    let body = ToolBody::of(&tool);
    let rapid = |x: Option<f64>, r: Option<f64>, a: f64| Move::Rapid { x, r, a: Some(a) };
    let cut = |x: f64, r: f64, a: f64| Move::Cut {
        x,
        r,
        a,
        feed: 300.0,
        plunge_cap: 60.0,
    };
    // the passes: X -4 to -1.15 at radius 6, every 4 degrees from 0 to 20
    let mut moves = vec![rapid(Some(-4.0), Some(32.0), 0.0), cut(-4.0, 6.0, 0.0)];
    for k in 0..6 {
        let a = 4.0 * k as f64;
        let (from, to) = if k % 2 == 0 {
            (-4.0, -1.15)
        } else {
            (-1.15, -4.0)
        };
        moves.push(cut(from, 6.0, a));
        moves.push(cut(to, 6.0, a));
    }
    moves.push(rapid(None, Some(32.0), 20.0));
    // the pass at X -1, in the middle of them: by rapid to 0.5 mm over the floor, then down
    let entry = moves.len();
    moves.extend([
        rapid(Some(-1.0), None, 10.0),
        rapid(None, Some(6.5), 10.0),
        cut(-1.0, 6.0, 10.0),
        cut(-1.0, 6.0, 12.0),
        rapid(None, Some(32.0), 12.0),
    ]);
    let (out, rep) = keep_shank_clear(
        &moves,
        Some((-4.0, 32.0, 0.0)),
        &mut map,
        (10.0, -12.0, 0.0),
        2,
        &Cutter::Ball { radius: 1.0 },
        &body,
        32.0,
        60.0,
        &bar_path,
    );
    // (nothing left out: the flutes are long, and there is a way in)
    assert_eq!((rep.dropped, rep.no_way_in), (0, 0), "{rep:?}");
    // the tool's radius after each move, and whether the move is a rapid
    let mut r_now = 32.0;
    let mut x_now = -4.0;
    let mut low: Vec<(f64, f64)> = Vec::new();
    let mut cuts_at_front = 0;
    for m in &out {
        match m {
            Move::Rapid { x, r, .. } => {
                x_now = x.unwrap_or(x_now);
                r_now = r.unwrap_or(r_now);
                // (a rapid with the ball within reach of the front face, below the bar's top)
                if x_now > -1.1 && r_now < 10.0 {
                    low.push((x_now, r_now));
                }
            }
            Move::Cut { x, r, .. } => {
                (x_now, r_now) = (*x, *r);
                if x_now > -1.1 && r_now < 6.0 + 1e-9 {
                    cuts_at_front += 1;
                }
            }
            Move::Plunge { r, .. } => {
                r_now = *r;
                if x_now > -1.1 && r_now < 6.0 + 1e-9 {
                    cuts_at_front += 1;
                }
            }
            _ => {}
        }
    }
    assert!(
        low.is_empty(),
        "rapids through the skin at the front face: {low:?} (the entry: {:?})",
        &moves[entry..]
    );
    // (the pass itself is cut: down to the floor at X -1, and round to A 12)
    assert!(cuts_at_front >= 2, "{out:?}");
    assert!(rep.changed, "{rep:?}");
}

// (2026-12-25) Stock narrower than a cell of the stock map, between cuts.

/// The tool's X and radius after each of `out`'s moves (from X `x0`, radius `r0`, A `a0`), with
/// the rapids that end below `under` where `near(x, a)`.
fn low_rapids(
    out: &[Move],
    (x0, r0, a0): (f64, f64, f64),
    under: f64,
    near: &dyn Fn(f64, f64) -> bool,
) -> Vec<(f64, f64, f64)> {
    let (mut x_now, mut r_now, mut a_now) = (x0, r0, a0);
    let mut low = Vec::new();
    for m in out {
        match m {
            Move::Rapid { x, r, a } => {
                x_now = x.unwrap_or(x_now);
                r_now = r.unwrap_or(r_now);
                a_now = a.unwrap_or(a_now);
                if r_now < under && near(x_now, a_now) {
                    low.push((x_now, r_now, a_now));
                }
            }
            Move::Cut { x, r, a, .. } => (x_now, r_now, a_now) = (*x, *r, *a),
            Move::Plunge { r, .. } => r_now = *r,
            _ => {}
        }
    }
    low
}

/// The skin of stock at the bar's front face left by an operation before the flowline (passes
/// 1.15 mm short of the front, as in the test above): the stock map's last row is cut, and the
/// skin, a row of its own started from that row, started cut. The flowline after it comes in a
/// ball's radius from the front: its rapid down to 0.5 mm over its start went through the skin.
/// Given the bar as it came and the moves before (`Before`), the way in is tested on the stock
/// those moves leave at a finer grain: no rapid goes below the bar's top there.
#[test]
fn a_rapid_down_beside_the_skin_an_earlier_operation_left_stays_over_it() {
    use marcam::collision::ToolBody;
    use marcam::dropcutter::Cutter;
    use marcam::job::{Stock, Tool, ToolShape};
    use marcam::sim::{Grid, RadialMap};
    use marcam::strategy::flowline_reach::{keep_shank_clear_with, Before, LeadIn};
    let bar = RadialMap::of_stock(
        Grid::new(-13.0, 2.0, 0.3, 180),
        &Stock {
            radius: 10.0,
            length: 12.0,
            section: None,
        },
    );
    let tool = Tool {
        flute_length: Some(18.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 2.0 })
    };
    let body = ToolBody::of(&tool);
    let cutter = Cutter::Ball { radius: 1.0 };
    let cut = |x: f64, r: f64, a: f64| Move::Cut {
        x,
        r,
        a,
        feed: 300.0,
        plunge_cap: 60.0,
    };
    // the operation before: X -4 to -1.15 at radius 6, every 4 degrees from 0 to 20
    let mut prior = vec![
        Move::ToolChange { tool: 2, rpm: 0 },
        Move::Rapid {
            x: Some(-4.0),
            r: Some(32.0),
            a: Some(0.0),
        },
        cut(-4.0, 6.0, 0.0),
    ];
    for k in 0..6 {
        let a = 4.0 * k as f64;
        let (from, to) = if k % 2 == 0 {
            (-4.0, -1.15)
        } else {
            (-1.15, -4.0)
        };
        prior.push(cut(from, 6.0, a));
        prior.push(cut(to, 6.0, a));
    }
    prior.push(Move::Rapid {
        x: None,
        r: Some(32.0),
        a: Some(20.0),
    });
    let (mut map, before) = Before::cut(bar, &[bar_path(prior)], &|_| Some(cutter));
    // the flowline: in at X -1, A 10, by rapid to 0.5 mm over its start
    let moves = vec![
        Move::Rapid {
            x: Some(-1.0),
            r: Some(32.0),
            a: Some(10.0),
        },
        Move::Rapid {
            x: None,
            r: Some(6.5),
            a: Some(10.0),
        },
        cut(-1.0, 6.0, 10.0),
        cut(-1.0, 6.0, 12.0),
        Move::Rapid {
            x: None,
            r: Some(32.0),
            a: Some(12.0),
        },
    ];
    let (out, rep) = keep_shank_clear_with(
        &moves,
        Some((-4.0, 32.0, 20.0)),
        &mut map,
        (10.0, -12.0, 0.0),
        2,
        &cutter,
        &body,
        32.0,
        60.0,
        LeadIn::default(),
        Some(&before),
        &bar_path,
    );
    assert_eq!((rep.dropped, rep.no_way_in), (0, 0), "{rep:?}");
    let low = low_rapids(&out, (-4.0, 32.0, 20.0), 10.0, &|x, _| x > -1.1);
    assert!(
        low.is_empty(),
        "rapids through the skin the operation before left: {low:?} ({out:?})"
    );
    // (the pass is cut: down to its start and round to A 12)
    assert!(
        out.iter().any(
            |m| matches!(m, Move::Cut { x, r, a, .. } if *x == -1.0 && *r == 6.0 && *a == 12.0)
        ),
        "{out:?}"
    );
    assert!(rep.changed, "{rep:?}");
}

/// The sliver between two cuts the flowline's own passes made (as rotary flowline cutting one
/// way leaves them beside the holes its passes' plunges make at the end they all start from): a
/// 2 mm ball plunged 4 mm into a bar 10 mm in radius and along X, at A 0 and at A 12, whose
/// slots are 2.09 mm apart at the bar's top. Between them stands a sliver 0.09 mm wide and
/// 0.43 mm high; the stock map (columns 2 degrees apart, cut where the tool covers their
/// centre) has its columns either side of it in the slots and reads it as cut. A pass after them
/// at A 6, between the slots, came down by rapid to 0.5 mm over its start through it (rotary flowline over the axis,
/// cutting one way: 29 of 180 ways in went 0.12 mm into such slivers, found by an independent
/// check). Its rapid stops over it now.
#[test]
fn a_rapid_down_between_the_cuts_of_passes_before_stays_over_the_sliver_between_them() {
    use marcam::collision::ToolBody;
    use marcam::dropcutter::Cutter;
    use marcam::job::{Stock, Tool, ToolShape};
    use marcam::sim::{Grid, RadialMap};
    use marcam::strategy::flowline_reach::keep_shank_clear;
    let mut map = RadialMap::of_stock(
        Grid::new(-13.0, 2.0, 0.3, 180),
        &Stock {
            radius: 10.0,
            length: 12.0,
            section: None,
        },
    );
    let tool = Tool {
        flute_length: Some(18.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 2.0 })
    };
    let body = ToolBody::of(&tool);
    let rapid = |x: Option<f64>, r: Option<f64>, a: f64| Move::Rapid { x, r, a: Some(a) };
    let plunge = |r: f64| Move::Plunge { r, feed: 60.0 };
    let cut = |x: f64, r: f64, a: f64| Move::Cut {
        x,
        r,
        a,
        feed: 300.0,
        plunge_cap: 60.0,
    };
    // each pass: by rapid to just over the bar (or 0.5 mm over its start), down at the plunge
    // feed, along X to X -8, and up: a slot 2 mm wide
    let pass = |x: f64, over: f64, a: f64| {
        vec![
            rapid(Some(x), Some(32.0), a),
            rapid(None, Some(over), a),
            plunge(6.0),
            cut(-8.0, 6.0, a),
            rapid(None, Some(32.0), a),
        ]
    };
    let mut moves = pass(-2.0, 11.0, 0.0);
    moves.extend(pass(-2.0, 11.0, 12.0));
    let third = moves.len();
    moves.extend(pass(-5.0, 6.5, 6.0));
    let (out, rep) = keep_shank_clear(
        &moves,
        Some((-2.0, 32.0, 0.0)),
        &mut map,
        (10.0, -12.0, 0.0),
        2,
        &Cutter::Ball { radius: 1.0 },
        &body,
        32.0,
        60.0,
        &bar_path,
    );
    assert_eq!((rep.dropped, rep.no_way_in), (0, 0), "{rep:?}");
    // (the first two passes as planned)
    assert_eq!(out[..third], moves[..third], "{out:?}");
    // (no rapid of the third below the sliver's top, 10 mm)
    let low = low_rapids(&out[third..], (-8.0, 32.0, 12.0), 10.0, &|_, a| {
        (a - 6.0).abs() < 1e-9
    });
    assert!(
        low.is_empty(),
        "rapids through the sliver between the slots: {low:?} ({:?})",
        &out[third..]
    );
    // (its pass is cut, from its start at the plunge feed)
    assert!(
        out[third..].iter().any(
            |m| matches!(m, Move::Cut { x, r, a, .. } if *x == -8.0 && *r == 6.0 && *a == 6.0)
        ),
        "{out:?}"
    );
    assert!(rep.changed, "{rep:?}");
}

/// Short pieces the moves left out leave side by side are cut in one go (roadmap, review item C4:
/// Mar's impeller-13 with Wrap the blades' end faces had 20 pieces of one move each, 0.03 mm round
/// the axis after a 4 mm plunge at F60, 4 a blade side by side on the hub's floor, each with its
/// own way in). A wall of stock 25 mm from the axis (X -5 to -3.5) beside a hole down to radius 3:
/// the passes across the wall are left out for the shank (18 mm of flutes), and the turn at the
/// passes' end in the hole (half a degree, 0.03 mm) comes on its own, twice. Half a degree apart
/// (0.03 mm), the second is cut on from the first, at the feed, with no way in of its own; 10
/// degrees apart (0.5 mm), each keeps its own. Nothing is left out that was not.
#[test]
fn short_pieces_side_by_side_share_a_way_in() {
    use marcam::collision::ToolBody;
    use marcam::dropcutter::Cutter;
    use marcam::job::{Tool, ToolShape};
    use marcam::strategy::flowline_reach::keep_shank_clear;
    // (a shank a little wider than the ball, its holder over the wall)
    let tool = Tool {
        flute_length: Some(18.0),
        shank_diameter: Some(2.6),
        stickout: Some(30.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 2.0 })
    };
    let body = ToolBody::of(&tool);
    let cut = |x: f64, a: f64| Move::Cut {
        x,
        r: 3.0,
        a,
        feed: 300.0,
        plunge_cap: 60.0,
    };
    // (two zigzag passes along X, each turning in the hole: the second's turn from A `b`)
    let plan = |b: f64| {
        let mut map = stepped(3.0);
        let g = map.grid;
        for i in 0..g.nx {
            if (-5.0..=-3.5).contains(&g.x(i)) {
                for j in 0..g.na {
                    map.r[i * g.na + j] = 25.0;
                }
            }
        }
        let moves = vec![
            Move::Rapid {
                x: Some(-12.0),
                r: Some(32.0),
                a: Some(0.0),
            },
            Move::Plunge { r: 3.0, feed: 60.0 },
            cut(-11.0, 0.0),
            cut(-2.0, 0.0),
            cut(-2.0, 0.5),
            cut(-11.0, 0.5),
            cut(-12.0, 0.5),
            cut(-12.0, b),
            cut(-11.0, b),
            cut(-2.0, b),
            cut(-2.0, b + 0.5),
            cut(-11.0, b + 0.5),
            cut(-12.0, b + 0.5),
            Move::Rapid {
                x: None,
                r: Some(32.0),
                a: None,
            },
        ];
        keep_shank_clear(
            &moves,
            Some((-12.0, 32.0, 0.0)),
            &mut map,
            (30.0, -12.0, 0.0),
            2,
            &Cutter::Ball { radius: 1.0 },
            &body,
            32.0,
            60.0,
            &bar_path,
        )
    };
    // (where the tool comes down below the safe radius)
    let downs = |out: &[Move]| {
        let mut x = -12.0;
        let mut at = Vec::new();
        for m in out {
            match *m {
                Move::Rapid { x: nx, r, .. } => {
                    x = nx.unwrap_or(x);
                    if r.is_some_and(|r| r < 31.0) {
                        at.push(x);
                    }
                }
                Move::Cut { x: nx, .. } => x = nx,
                _ => {}
            }
        }
        at
    };
    let at = |out: &[Move], x0: f64, a0: f64| {
        out.iter()
            .position(|m| matches!(m, Move::Cut { x, a, .. } if *x == x0 && *a == a0))
    };
    // (half a degree apart: one way in down into the hole, the second turn cut on from the first,
    // the link between them at the feed, and the passes after as they were)
    let (out, rep) = plan(1.0);
    assert_eq!(
        (rep.dropped, rep.no_way_in, rep.merged),
        (4, 0, 1),
        "{rep:?}"
    );
    let hole: Vec<f64> = downs(&out).into_iter().filter(|&x| x > -5.0).collect();
    assert_eq!(hole, [-2.0], "{out:?}");
    let (first, link, second) = (
        at(&out, -2.0, 0.5),
        at(&out, -2.0, 1.0),
        at(&out, -2.0, 1.5),
    );
    assert!(
        matches!((first, link, second), (Some(f), Some(l), Some(s)) if l == f + 1 && s == l + 1),
        "{out:?}"
    );
    for a in [0.5, 1.0, 1.5] {
        assert!(at(&out, -12.0, a).is_some(), "{out:?}");
    }
    // (10 degrees apart, 0.5 mm: each its own way in, as before)
    let (out, rep) = plan(10.0);
    assert_eq!(
        (rep.dropped, rep.no_way_in, rep.merged),
        (4, 0, 0),
        "{rep:?}"
    );
    let hole: Vec<f64> = downs(&out).into_iter().filter(|&x| x > -5.0).collect();
    assert_eq!(hole, [-2.0, -2.0], "{out:?}");
}

/// The stock down to radius 3, but for the bands `(from X, to X, radius)` all round the axis.
fn banded(bands: &[(f64, f64, f32)]) -> marcam::sim::RadialMap {
    let mut map = stepped(3.0);
    let g = map.grid;
    for i in 0..g.nx {
        let x = g.x(i);
        if let Some(&(_, _, r)) = bands.iter().find(|b| (b.0..=b.1).contains(&x)) {
            for j in 0..g.na {
                map.r[i * g.na + j] = r;
            }
        }
    }
    map
}

/// The stock beside a wall the shank cannot pass (X -5 to -3.5, 25 mm from the axis), the rest
/// down to radius 3.
fn walled() -> marcam::sim::RadialMap {
    banded(&[(-5.0, -3.5, 25.0)])
}

/// A zigzag pass at radius 3 from X -12 across the wall to X `x_in` at A `a` (left out there), a
/// turn in the hole to `end` (a piece of its own), and back across the wall (left out) to X -12;
/// or, `retract_after_turn`, up from the turn by its own retract.
fn turn_pass(x_in: f64, a: f64, end: (f64, f64), retract_after_turn: bool) -> Vec<Move> {
    let cut = |x: f64, a: f64| Move::Cut {
        x,
        r: 3.0,
        a,
        feed: 300.0,
        plunge_cap: 60.0,
    };
    let up = Move::Rapid {
        x: None,
        r: Some(32.0),
        a: None,
    };
    let mut v = vec![
        Move::Rapid {
            x: Some(-12.0),
            r: Some(32.0),
            a: Some(a),
        },
        Move::Plunge { r: 3.0, feed: 60.0 },
        cut(-11.0, a),
        cut(x_in, a),
        cut(end.0, end.1),
    ];
    if retract_after_turn {
        v.push(up);
        return v;
    }
    v.extend([cut(-11.0, end.1), cut(-12.0, end.1), up]);
    v
}

/// The ball at radius 1 with 18 mm of flutes, a shank `shank` mm across, its holder over the walls.
fn walled_tool(shank: f64) -> marcam::collision::ToolBody {
    use marcam::job::{Tool, ToolShape};
    marcam::collision::ToolBody::of(&Tool {
        flute_length: Some(18.0),
        shank_diameter: Some(shank),
        stickout: Some(30.0),
        ..Tool::new(2, "ball", ToolShape::Ball { diameter: 2.0 })
    })
}

/// Where each move takes the tool (X, radius, A), from (X -12, 32, A 0).
fn walk(out: &[Move]) -> Vec<(f64, f64, f64)> {
    let (mut x, mut r, mut a) = (-12.0, 32.0, 0.0);
    out.iter()
        .map(|m| {
            match *m {
                Move::Rapid {
                    x: nx,
                    r: nr,
                    a: na,
                } => (x, r, a) = (nx.unwrap_or(x), nr.unwrap_or(r), na.unwrap_or(a)),
                Move::Plunge { r: nr, .. } => r = nr,
                Move::Cut {
                    x: nx,
                    r: nr,
                    a: na,
                    ..
                } => (x, r, a) = (nx, nr, na),
                _ => {}
            }
            (x, r, a)
        })
        .collect()
}

/// Where the tool comes down below the safe radius by rapid in the hole (X past the wall).
fn downs_in_hole(out: &[Move]) -> usize {
    out.iter()
        .zip(walk(out))
        .filter(|(m, p)| matches!(m, Move::Rapid { .. }) && p.1 < 31.0 && p.0 > -5.0)
        .count()
}

/// After short pieces are cut on from a piece whose pass then goes up by its own retract (the
/// turn the last move before it), the tool goes up where the chain ends, straight up: before
/// (review of 3dd74c03) the retract, planned from the head's end, was made as a rapid from the
/// chain's end slanting round the axis to the head's A, and the stock map had it straight up
/// there. The stock map the clearing leaves is the one the moves it writes cut.
#[test]
fn after_short_pieces_cut_on_the_tool_goes_straight_up() {
    use marcam::dropcutter::Cutter;
    use marcam::strategy::flowline_reach::keep_shank_clear;
    let body = walled_tool(2.6);
    let cutter = Cutter::Ball { radius: 1.0 };
    let mut moves = turn_pass(-2.0, 0.0, (-2.0, 0.5), true);
    moves.extend(turn_pass(-2.0, 1.0, (-2.0, 1.5), false));
    let mut map = walled();
    let (out, rep) = keep_shank_clear(
        &moves,
        Some((-12.0, 32.0, 0.0)),
        &mut map,
        (30.0, -12.0, 0.0),
        2,
        &cutter,
        &body,
        32.0,
        60.0,
        &bar_path,
    );
    assert_eq!(rep.merged, 1, "{rep:?} {out:?}");
    assert_eq!(downs_in_hole(&out), 1, "{out:?}");
    // (every rapid from below the safe radius goes straight up)
    let at = walk(&out);
    for (i, m) in out.iter().enumerate().skip(1) {
        let (p, q) = (at[i - 1], at[i]);
        if matches!(m, Move::Rapid { .. }) && p.1 < 31.0 && q.1 > p.1 + 1e-9 {
            assert!(
                (q.0 - p.0).abs() < 1e-9 && (q.2 - p.2).abs() < 1e-9,
                "move {i}, {m:?}, from {p:?} to {q:?}: {out:?}"
            );
        }
    }
    // (the stock map as the moves written cut it)
    let mut again = walled();
    let mut all = vec![
        Move::ToolChange { tool: 2, rpm: 0 },
        Move::Rapid {
            x: Some(-12.0),
            r: Some(32.0),
            a: Some(0.0),
        },
    ];
    all.extend(out.iter().cloned());
    for s in marcam::sim::segments(&[bar_path(all)]) {
        marcam::sim::apply_segment(&mut again, &s, Some(&cutter), 0.4);
    }
    let worst = map
        .r
        .iter()
        .zip(&again.r)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f32, f32::max);
    assert!(
        worst < 1e-4,
        "the stock map is {worst} mm off the moves written"
    );
}

/// A short piece that goes on past the comment that starts a pencil pass (the flowline's pencil
/// follows its pass with no way in between) is cut where it was, with its own way in: cut on
/// from the piece before it, it would be written before the comment, and its pencil moves read
/// as the passes' own (delta review of af476a7d).
#[test]
fn a_short_piece_across_the_pencils_start_is_not_cut_on() {
    use marcam::dropcutter::Cutter;
    use marcam::strategy::flowline_reach::{
        keep_shank_clear_marked, LeadIn, PENCIL_OFF, PENCIL_ON,
    };
    let body = walled_tool(2.6);
    let cutter = Cutter::Ball { radius: 1.0 };
    let mark = |text: &str| Move::Comment { text: text.into() };
    let mut moves = turn_pass(-2.0, 0.0, (-2.0, 0.5), true);
    let mut second = turn_pass(-2.0, 1.0, (-2.0, 1.5), false);
    // (the second piece's turn split in two, the pencil's comment between its halves)
    second.splice(
        4..4,
        [
            Move::Cut {
                x: -2.0,
                r: 3.0,
                a: 1.25,
                feed: 300.0,
                plunge_cap: 60.0,
            },
            mark(PENCIL_ON),
        ],
    );
    moves.extend(second);
    moves.push(mark(PENCIL_OFF));
    let mut map = walled();
    let (out, rep) = keep_shank_clear_marked(
        &moves,
        Some((-12.0, 32.0, 0.0)),
        &mut map,
        (30.0, -12.0, 0.0),
        2,
        &cutter,
        &body,
        32.0,
        60.0,
        LeadIn::default(),
        None,
        &bar_path,
    );
    assert_eq!(rep.merged, 0, "{rep:?} {out:?}");
    let plain: Vec<Move> = out
        .iter()
        .filter(|m| !matches!(m, Move::Comment { .. }))
        .cloned()
        .collect();
    assert_eq!(downs_in_hole(&plain), 2, "{out:?}");
    // (the pencil's comment after every move of the first pass, and before the second half)
    let on = out
        .iter()
        .position(|m| matches!(m, Move::Comment { text } if text == PENCIL_ON))
        .expect("the pencil's comment");
    let half = out
        .iter()
        .position(|m| matches!(m, Move::Cut { a, .. } if *a == 1.5))
        .expect("the second half");
    assert!(on < half, "{out:?}");
}

/// A short piece that would put the shank into the stock where it would be cut on is cut where it
/// was. A wall the shank cannot pass (X -6.5 to -5, 25 mm from the axis), a shoulder 7 mm from the
/// axis at X -3.9 to -3.5 (the ways in to the turns at X -2.5 stop over it: plunges of 4.25 mm),
/// and a ring of stock 25 mm from the axis at X -0.7 to 0, cut down to 10 mm by a pass round the
/// axis that comes between the pieces. The last piece goes 0.5 mm along X towards the ring, its
/// shank (3.2 mm) over it at its end: clear after the ring's pass, not before it. Three pieces side
/// by side, the ring's pass before the third: the chain breaks at the third, and in the round
/// after the second alone is cut on from the first (one way in for both, and the third its own).
/// Two, the ring's pass between them: the chain breaks at once and the first round stands (each
/// its own way in).
#[test]
fn a_short_piece_the_shank_cannot_reach_sooner_keeps_its_place() {
    use marcam::dropcutter::Cutter;
    use marcam::strategy::flowline_reach::keep_shank_clear;
    let body = walled_tool(3.2);
    let ring = [
        Move::Rapid {
            x: Some(-0.4),
            r: Some(32.0),
            a: Some(0.0),
        },
        Move::Plunge {
            r: 10.0,
            feed: 60.0,
        },
        Move::Cut {
            x: -0.4,
            r: 10.0,
            a: 360.0,
            feed: 300.0,
            plunge_cap: 60.0,
        },
        Move::Rapid {
            x: None,
            r: Some(32.0),
            a: None,
        },
    ];
    let plan = |moves: &[Move]| {
        let mut map = banded(&[(-6.5, -5.0, 25.0), (-3.9, -3.5, 7.0), (-0.7, 0.0, 25.0)]);
        keep_shank_clear(
            moves,
            Some((-12.0, 32.0, 0.0)),
            &mut map,
            (30.0, -12.0, 0.0),
            2,
            &Cutter::Ball { radius: 1.0 },
            &body,
            32.0,
            60.0,
            &bar_path,
        )
    };
    let has = |out: &[Move], x0: f64, a0: f64| {
        out.iter()
            .any(|m| matches!(m, Move::Cut { x, a, .. } if *x == x0 && *a == a0))
    };
    // (three: the first two as one, the third where it was)
    let mut moves = turn_pass(-2.5, 0.0, (-2.5, 0.5), false);
    moves.extend(turn_pass(-2.5, 1.0, (-2.5, 1.5), false));
    moves.extend(ring.iter().cloned());
    moves.extend(turn_pass(-2.5, 2.0, (-2.0, 2.0), false));
    let (out, rep) = plan(&moves);
    assert_eq!((rep.no_way_in, rep.merged), (0, 1), "{rep:?} {out:?}");
    assert_eq!(downs_in_hole(&out), 2, "{out:?}");
    assert!(has(&out, -2.5, 1.5) && has(&out, -2.0, 2.0), "{out:?}");
    let ring_at = out
        .iter()
        .position(|m| matches!(m, Move::Cut { r, .. } if *r == 10.0))
        .expect("the ring's pass");
    let third = out
        .iter()
        .position(|m| matches!(m, Move::Cut { x, .. } if *x == -2.0))
        .unwrap();
    assert!(third > ring_at, "{out:?}");
    // (two: none cut on, as the first round made them)
    let mut moves = turn_pass(-2.5, 0.0, (-2.5, 0.5), false);
    moves.extend(ring.iter().cloned());
    moves.extend(turn_pass(-2.5, 1.0, (-2.0, 1.0), false));
    let (out, rep) = plan(&moves);
    assert_eq!((rep.no_way_in, rep.merged), (0, 0), "{rep:?} {out:?}");
    assert_eq!(downs_in_hole(&out), 2, "{out:?}");
    assert!(has(&out, -2.5, 0.5) && has(&out, -2.0, 1.0), "{out:?}");
}
